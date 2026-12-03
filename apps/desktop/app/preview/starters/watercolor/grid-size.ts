/**
 * Sim grid sizing — new, small helper
 * the landing page doesn't need (its own grid is one fixed size,
 * `BASE_TEX_W`/`BASE_TEX_H` halved for desktop — `landing.js:1324`). The
 * picker's frame varies with the pane size (`grid-layout.ts`'s `frameSize`),
 * so the sim grid is sized to the frame's own aspect ratio instead of a
 * fixed box, around the landing's desktop 410×390 texels, never larger.
 *
 * The texel BUDGET below is fixed at the
 * landing's own desktop texel count (410 * 390 = 159,900), and every frame
 * aspect gets a grid of about that many texels, reshaped to fit — never
 * more, regardless of how wide or tall the actual frame is.
 */

const BUDGET = 410 * 390;

export interface GridSize {
  texW: number;
  texH: number;
}

export function sizeGridToAspect(frameWidth: number, frameHeight: number): GridSize {
  const aspect = Math.max(1, frameWidth) / Math.max(1, frameHeight);
  const texH = Math.max(1, Math.round(Math.sqrt(BUDGET / aspect)));
  const texW = Math.max(1, Math.round(texH * aspect));
  return { texW, texH };
}
