/**
 * A CSS `<time>` custom property, read in milliseconds, whichever unit it is written in.
 *
 * The release build's CSS minifier rewrites `500ms` as `.5s`. A bare `parseFloat` of the computed value read the
 * shipped wash as half a millisecond, so in the installed app every starter leg ended after one or two frames,
 * while the dev server (unminified) and every test (the raw stylesheet) played it in full.
 */
export function cssMs(el: Element | null, property: string, fallback: number): number {
  const raw = el ? getComputedStyle(el).getPropertyValue(property).trim() : "";
  const m = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(ms|s)$/i.exec(raw);
  const ms = m ? parseFloat(m[1]) * (m[2].toLowerCase() === "s" ? 1000 : 1) : NaN;
  return Number.isFinite(ms) && ms > 0 ? ms : fallback;
}
