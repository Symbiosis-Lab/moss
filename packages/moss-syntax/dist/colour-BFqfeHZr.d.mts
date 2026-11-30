//#region src/colour.d.ts
/** sRGB channels in 0..1; an oklch literal outside the sRGB gamut gives values past either end. */
interface Rgb {
  r: number;
  g: number;
  b: number;
}
type ColourFormat = {
  kind: 'hex';
  digits: 3 | 4 | 6 | 8;
  upper: boolean;
} | {
  kind: 'rgb';
  fn: string;
  comma: boolean;
  percent: boolean;
} | {
  kind: 'hsl';
  fn: string;
  comma: boolean;
  hueUnit: string;
  percent: boolean;
} | {
  kind: 'oklch';
  fn: string;
  percentL: boolean;
  hueUnit: string;
} | {
  kind: 'named';
  name: string;
};
interface ParsedColour {
  rgb: Rgb;
  alpha: number;
  /** The alpha exactly as written (`.5`, `50%`, the hex digits), or null when the literal has none. */
  alphaText: string | null;
  format: ColourFormat;
}
/** Every function name `parseColour` reads, lower-case. */
declare const COLOUR_FUNCTIONS: ReadonlySet<string>;
declare function isNamedColour(word: string): boolean;
/** A colour literal (`#abc`, `rgb(…)`, `hsl(…)`, `oklch(…)`, a colour name), or null for anything else. */
declare function parseColour(text: string): ParsedColour | null;
/** The picked colour written in `like`'s own syntax, with `like`'s alpha text. */
declare function formatColour(like: ParsedColour, rgb: Rgb): string;
/** `#rrggbb`, lower-case, clipped to the sRGB gamut: what `<input type="color">` takes and gives. */
declare function toHex(rgb: Rgb): string;
declare function inSrgbGamut(rgb: Rgb): boolean;
/** OKLCH (lightness 0..1, chroma, hue in degrees) as sRGB; out-of-gamut values pass either end. */
declare function oklchToRgb(l: number, c: number, hDeg: number): Rgb;
/** sRGB as OKLCH; an achromatic colour gets chroma and hue 0. */
declare function rgbToOklch(rgb: Rgb): {
  l: number;
  c: number;
  h: number;
};
/** WCAG 2 relative luminance of a colour clipped to sRGB. */
declare function relativeLuminance(rgb: Rgb): number;
/** WCAG 2 contrast of text over an opaque background; translucent text is composited over it first. */
declare function contrastRatio(text: ParsedColour, background: Rgb): number;
//#endregion
export { contrastRatio as a, isNamedColour as c, relativeLuminance as d, rgbToOklch as f, Rgb as i, oklchToRgb as l, ColourFormat as n, formatColour as o, toHex as p, ParsedColour as r, inSrgbGamut as s, COLOUR_FUNCTIONS as t, parseColour as u };