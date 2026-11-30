// CSS colour values as an editor reads and writes them: parse a literal into
// sRGB, and write a picked colour back in the literal's own syntax, so a
// picker edit changes the numbers and nothing else (the function name, the
// comma or space style, the hue unit and the alpha text are kept).

/** sRGB channels in 0..1; an oklch literal outside the sRGB gamut gives values past either end. */
export interface Rgb { r: number; g: number; b: number }

export type ColourFormat =
  | { kind: 'hex'; digits: 3 | 4 | 6 | 8; upper: boolean }
  | { kind: 'rgb'; fn: string; comma: boolean; percent: boolean }
  | { kind: 'hsl'; fn: string; comma: boolean; hueUnit: string; percent: boolean }
  | { kind: 'oklch'; fn: string; percentL: boolean; hueUnit: string }
  | { kind: 'named'; name: string };

export interface ParsedColour {
  rgb: Rgb;
  alpha: number;
  /** The alpha exactly as written (`.5`, `50%`, the hex digits), or null when the literal has none. */
  alphaText: string | null;
  format: ColourFormat;
}

// CSS Color 4 named colours (the 148 names), as `name:rrggbb`.
const NAMED_TABLE =
  'aliceblue:f0f8ff antiquewhite:faebd7 aqua:00ffff aquamarine:7fffd4 azure:f0ffff beige:f5f5dc ' +
  'bisque:ffe4c4 black:000000 blanchedalmond:ffebcd blue:0000ff blueviolet:8a2be2 brown:a52a2a ' +
  'burlywood:deb887 cadetblue:5f9ea0 chartreuse:7fff00 chocolate:d2691e coral:ff7f50 ' +
  'cornflowerblue:6495ed cornsilk:fff8dc crimson:dc143c cyan:00ffff darkblue:00008b darkcyan:008b8b ' +
  'darkgoldenrod:b8860b darkgray:a9a9a9 darkgreen:006400 darkgrey:a9a9a9 darkkhaki:bdb76b ' +
  'darkmagenta:8b008b darkolivegreen:556b2f darkorange:ff8c00 darkorchid:9932cc darkred:8b0000 ' +
  'darksalmon:e9967a darkseagreen:8fbc8f darkslateblue:483d8b darkslategray:2f4f4f ' +
  'darkslategrey:2f4f4f darkturquoise:00ced1 darkviolet:9400d3 deeppink:ff1493 deepskyblue:00bfff ' +
  'dimgray:696969 dimgrey:696969 dodgerblue:1e90ff firebrick:b22222 floralwhite:fffaf0 ' +
  'forestgreen:228b22 fuchsia:ff00ff gainsboro:dcdcdc ghostwhite:f8f8ff gold:ffd700 ' +
  'goldenrod:daa520 gray:808080 green:008000 greenyellow:adff2f grey:808080 honeydew:f0fff0 ' +
  'hotpink:ff69b4 indianred:cd5c5c indigo:4b0082 ivory:fffff0 khaki:f0e68c lavender:e6e6fa ' +
  'lavenderblush:fff0f5 lawngreen:7cfc00 lemonchiffon:fffacd lightblue:add8e6 lightcoral:f08080 ' +
  'lightcyan:e0ffff lightgoldenrodyellow:fafad2 lightgray:d3d3d3 lightgreen:90ee90 lightgrey:d3d3d3 ' +
  'lightpink:ffb6c1 lightsalmon:ffa07a lightseagreen:20b2aa lightskyblue:87cefa ' +
  'lightslategray:778899 lightslategrey:778899 lightsteelblue:b0c4de lightyellow:ffffe0 lime:00ff00 ' +
  'limegreen:32cd32 linen:faf0e6 magenta:ff00ff maroon:800000 mediumaquamarine:66cdaa ' +
  'mediumblue:0000cd mediumorchid:ba55d3 mediumpurple:9370db mediumseagreen:3cb371 ' +
  'mediumslateblue:7b68ee mediumspringgreen:00fa9a mediumturquoise:48d1cc mediumvioletred:c71585 ' +
  'midnightblue:191970 mintcream:f5fffa mistyrose:ffe4e1 moccasin:ffe4b5 navajowhite:ffdead ' +
  'navy:000080 oldlace:fdf5e6 olive:808000 olivedrab:6b8e23 orange:ffa500 orangered:ff4500 ' +
  'orchid:da70d6 palegoldenrod:eee8aa palegreen:98fb98 paleturquoise:afeeee palevioletred:db7093 ' +
  'papayawhip:ffefd5 peachpuff:ffdab9 peru:cd853f pink:ffc0cb plum:dda0dd powderblue:b0e0e6 ' +
  'purple:800080 rebeccapurple:663399 red:ff0000 rosybrown:bc8f8f royalblue:4169e1 ' +
  'saddlebrown:8b4513 salmon:fa8072 sandybrown:f4a460 seagreen:2e8b57 seashell:fff5ee sienna:a0522d ' +
  'silver:c0c0c0 skyblue:87ceeb slateblue:6a5acd slategray:708090 slategrey:708090 snow:fffafa ' +
  'springgreen:00ff7f steelblue:4682b4 tan:d2b48c teal:008080 thistle:d8bfd8 tomato:ff6347 ' +
  'turquoise:40e0d0 violet:ee82ee wheat:f5deb3 white:ffffff whitesmoke:f5f5f5 yellow:ffff00 ' +
  'yellowgreen:9acd32';

const NAMED: ReadonlyMap<string, string> = new Map(
  NAMED_TABLE.trim().split(/\s+/).map((pair) => pair.split(':') as [string, string]),
);

const FUNCTIONS = /^(rgba?|hsla?|oklch)\(\s*([^()]*)\)$/i;

/** Every function name `parseColour` reads, lower-case. */
export const COLOUR_FUNCTIONS: ReadonlySet<string> = new Set(['rgb', 'rgba', 'hsl', 'hsla', 'oklch']);

export function isNamedColour(word: string): boolean {
  return NAMED.has(word.toLowerCase());
}

/** A colour literal (`#abc`, `rgb(…)`, `hsl(…)`, `oklch(…)`, a colour name), or null for anything else. */
export function parseColour(text: string): ParsedColour | null {
  const src = text.trim();
  if (src.startsWith('#')) return parseHex(src);
  const named = NAMED.get(src.toLowerCase());
  if (named) return { ...parseHex(`#${named}`)!, format: { kind: 'named', name: src } };
  const m = FUNCTIONS.exec(src);
  if (!m) return null;
  const fn = m[1];
  const args = splitArgs(m[2]);
  if (!args) return null;
  const { channels, alphaText, comma } = args;
  if (channels.length !== 3) return null;
  const alpha = alphaText === null ? 1 : alphaOf(alphaText);
  if (alpha === null) return null;
  const lower = fn.toLowerCase();
  let rgb: Rgb | null = null;
  let format: ColourFormat;
  if (lower.startsWith('rgb')) {
    const percent = channels[0].endsWith('%');
    const [r, g, b] = channels.map((c) => fraction(c, 255));
    rgb = r === null || g === null || b === null ? null : { r, g, b };
    format = { kind: 'rgb', fn, comma, percent };
  } else if (lower.startsWith('hsl')) {
    const h = hueOf(channels[0]);
    const s = fraction(channels[1], 100);
    const l = fraction(channels[2], 100);
    rgb = h === null || s === null || l === null ? null : hslToRgb(h.degrees, s, l);
    format = { kind: 'hsl', fn, comma, hueUnit: h?.unit ?? '', percent: channels[1].endsWith('%') };
  } else {
    const percentL = channels[0].endsWith('%');
    const l = percentL ? fraction(channels[0], 100) : numberOf(channels[0]);
    const c = channels[1].endsWith('%') ? scaled(channels[1], 0.4 / 100) : numberOf(channels[1]);
    const h = hueOf(channels[2]);
    rgb = l === null || c === null || h === null ? null : oklchToRgb(l, c, h.degrees);
    format = { kind: 'oklch', fn, percentL, hueUnit: h?.unit ?? '' };
  }
  return rgb ? { rgb, alpha, alphaText, format } : null;
}

function parseHex(src: string): ParsedColour | null {
  const hex = src.slice(1);
  if (!/^[0-9a-f]+$/i.test(hex) || ![3, 4, 6, 8].includes(hex.length)) return null;
  const digits = hex.length as 3 | 4 | 6 | 8;
  const full = digits <= 4 ? hex.replace(/./g, (d) => d + d) : hex;
  const byte = (i: number) => parseInt(full.slice(i * 2, i * 2 + 2), 16) / 255;
  const hasAlpha = digits === 4 || digits === 8;
  return {
    rgb: { r: byte(0), g: byte(1), b: byte(2) },
    alpha: hasAlpha ? byte(3) : 1,
    alphaText: hasAlpha ? hex.slice(digits === 4 ? 3 : 6) : null,
    format: { kind: 'hex', digits, upper: hex !== hex.toLowerCase() },
  };
}

function splitArgs(body: string): { channels: string[]; alphaText: string | null; comma: boolean } | null {
  if (body.includes(',')) {
    const parts = body.split(',').map((p) => p.trim());
    if (parts.length < 3 || parts.length > 4 || parts.some((p) => p === '')) return null;
    return { channels: parts.slice(0, 3), alphaText: parts[3] ?? null, comma: true };
  }
  const [main, alpha, extra] = body.split('/');
  if (extra !== undefined) return null;
  const alphaText = alpha === undefined ? null : alpha.trim();
  if (alphaText === '') return null;
  return { channels: main.trim().split(/\s+/), alphaText, comma: false };
}

function numberOf(text: string): number | null {
  if (text.toLowerCase() === 'none') return 0;
  const n = Number(text);
  return Number.isFinite(n) ? n : null;
}

/** `50%` as 0.5, or a bare number divided by `max` (`128` of 255). */
function fraction(text: string, max: number): number | null {
  return text.endsWith('%') ? scaled(text, 1 / 100) : scaled(text, 1 / max);
}

function scaled(text: string, by: number): number | null {
  const n = numberOf(text.endsWith('%') ? text.slice(0, -1) : text);
  return n === null ? null : n * by;
}

function alphaOf(text: string): number | null {
  const a = text.endsWith('%') ? scaled(text, 1 / 100) : numberOf(text);
  return a === null ? null : Math.min(1, Math.max(0, a));
}

const HUE_UNITS: Record<string, number> = { '': 1, deg: 1, grad: 0.9, rad: 180 / Math.PI, turn: 360 };

function hueOf(text: string): { degrees: number; unit: string } | null {
  const m = /^(-?[\d.]+(?:e-?\d+)?|none)(deg|grad|rad|turn)?$/i.exec(text);
  if (!m) return null;
  const n = numberOf(m[1]);
  const unit = (m[2] ?? '').toLowerCase();
  return n === null ? null : { degrees: n * HUE_UNITS[unit], unit };
}

/** The picked colour written in `like`'s own syntax, with `like`'s alpha text. */
export function formatColour(like: ParsedColour, rgb: Rgb): string {
  const f = like.format;
  switch (f.kind) {
    case 'named': {
      const hex = toHex(rgb).slice(1);
      if (NAMED.get(f.name.toLowerCase()) === hex) return f.name;
      for (const [name, value] of NAMED) if (value === hex) return name;
      return `#${hex}`;
    }
    case 'hex': return formatHex(f, like.alphaText, rgb);
    case 'rgb': {
      const ch = [rgb.r, rgb.g, rgb.b].map((v) => clamp01(v));
      const parts = ch.map((v) => (f.percent ? `${round(v * 100, 1)}%` : `${Math.round(v * 255)}`));
      return fn(f.fn, parts, like.alphaText, f.comma);
    }
    case 'hsl': {
      const { h, s, l } = rgbToHsl(rgb);
      const hue = `${round(h / HUE_UNITS[f.hueUnit], f.hueUnit === 'rad' || f.hueUnit === 'turn' ? 3 : 0)}${f.hueUnit}`;
      const pct = (v: number) => `${round(v * 100, 1)}${f.percent ? '%' : ''}`;
      return fn(f.fn, [hue, pct(s), pct(l)], like.alphaText, f.comma);
    }
    case 'oklch': {
      const { l, c, h } = rgbToOklch(rgb);
      const lightness = f.percentL ? `${round(l * 100, 2)}%` : `${round(l, 4)}`;
      const hue = `${round(h / HUE_UNITS[f.hueUnit], f.hueUnit === 'rad' || f.hueUnit === 'turn' ? 4 : 2)}${f.hueUnit}`;
      return fn(f.fn, [lightness, `${round(c, 4)}`, hue], like.alphaText, false);
    }
  }
}

function formatHex(f: Extract<ColourFormat, { kind: 'hex' }>, alphaText: string | null, rgb: Rgb): string {
  const bytes = toHex(rgb).slice(1);
  const alpha = alphaText === null ? '' : alphaText.length === 1 ? alphaText + alphaText : alphaText;
  const full = bytes + alpha;
  const short = f.digits <= 4 && /^(?:(.)\1)+$/.test(full) ? full.replace(/(.)\1/g, '$1') : full;
  return `#${f.upper ? short.toUpperCase() : short}`;
}

function fn(name: string, parts: string[], alphaText: string | null, comma: boolean): string {
  if (comma) return `${name}(${[...parts, ...(alphaText === null ? [] : [alphaText])].join(', ')})`;
  return `${name}(${parts.join(' ')}${alphaText === null ? '' : ` / ${alphaText}`})`;
}

const clamp01 = (v: number) => Math.min(1, Math.max(0, v));
const round = (v: number, places: number) => Number(v.toFixed(places)) + 0;

/** `#rrggbb`, lower-case, clipped to the sRGB gamut: what `<input type="color">` takes and gives. */
export function toHex(rgb: Rgb): string {
  return `#${[rgb.r, rgb.g, rgb.b].map((v) => Math.round(clamp01(v) * 255).toString(16).padStart(2, '0')).join('')}`;
}

export function inSrgbGamut(rgb: Rgb): boolean {
  const e = 1e-4;
  return [rgb.r, rgb.g, rgb.b].every((v) => v >= -e && v <= 1 + e);
}

function hslToRgb(hue: number, s: number, l: number): Rgb {
  const h = ((hue % 360) + 360) % 360;
  const k = (n: number) => (n + h / 30) % 12;
  const a = clamp01(s) * Math.min(l, 1 - l);
  const f = (n: number) => l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1));
  return { r: f(0), g: f(8), b: f(4) };
}

function rgbToHsl(rgb: Rgb): { h: number; s: number; l: number } {
  const [r, g, b] = [rgb.r, rgb.g, rgb.b].map(clamp01);
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  const d = max - min;
  if (d === 0) return { h: 0, s: 0, l };
  const s = d / (1 - Math.abs(2 * l - 1));
  const h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return { h: (h * 60 + 360) % 360, s, l };
}

const toLinear = (v: number) => (Math.abs(v) <= 0.04045 ? v / 12.92 : Math.sign(v) * ((Math.abs(v) + 0.055) / 1.055) ** 2.4);
const toGamma = (v: number) => (Math.abs(v) <= 0.0031308 ? v * 12.92 : Math.sign(v) * (1.055 * Math.abs(v) ** (1 / 2.4) - 0.055));

// OKLab matrices from Björn Ottosson's reference implementation.
/** OKLCH (lightness 0..1, chroma, hue in degrees) as sRGB; out-of-gamut values pass either end. */
export function oklchToRgb(l: number, c: number, hDeg: number): Rgb {
  const h = (hDeg * Math.PI) / 180;
  const a = c * Math.cos(h);
  const b = c * Math.sin(h);
  const l_ = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m_ = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s_ = (l - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return {
    r: toGamma(4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_),
    g: toGamma(-1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_),
    b: toGamma(-0.0041960863 * l_ - 0.7034186147 * m_ + 1.707614701 * s_),
  };
}

/** sRGB as OKLCH; an achromatic colour gets chroma and hue 0. */
export function rgbToOklch(rgb: Rgb): { l: number; c: number; h: number } {
  const [r, g, b] = [rgb.r, rgb.g, rgb.b].map(toLinear);
  const l_ = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m_ = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s_ = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const L = 0.2104542553 * l_ + 0.793617785 * m_ - 0.0040720468 * s_;
  const A = 1.9779984951 * l_ - 2.428592205 * m_ + 0.4505937099 * s_;
  const B = 0.0259040371 * l_ + 0.7827717662 * m_ - 0.808675766 * s_;
  const c = Math.hypot(A, B);
  // An achromatic colour has no hue; 0 keeps the written value tidy.
  const h = c < 1e-4 ? 0 : ((Math.atan2(B, A) * 180) / Math.PI + 360) % 360;
  return { l: L, c: c < 1e-4 ? 0 : c, h };
}

/** WCAG 2 relative luminance of a colour clipped to sRGB. */
export function relativeLuminance(rgb: Rgb): number {
  const [r, g, b] = [rgb.r, rgb.g, rgb.b].map((v) => toLinear(clamp01(v)));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG 2 contrast of text over an opaque background; translucent text is composited over it first. */
export function contrastRatio(text: ParsedColour, background: Rgb): number {
  const a = text.alpha;
  const over = (t: number, b: number) => clamp01(t) * a + clamp01(b) * (1 - a);
  const shown = { r: over(text.rgb.r, background.r), g: over(text.rgb.g, background.g), b: over(text.rgb.b, background.b) };
  const [hi, lo] = [relativeLuminance(shown), relativeLuminance(background)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}
