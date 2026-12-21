import { describe, expect, test } from 'vitest';
import { contrastRatio, formatColour, inSrgbGamut, oklchToRgb, parseColour, rgbToOklch, toHex } from '../colour.js';

const rewrite = (literal: string, hex: string) => {
  const like = parseColour(literal)!;
  const picked = parseColour(hex)!.rgb;
  return formatColour(like, picked);
};

describe('parseColour', () => {
  test.each([
    ['#f08', '#ff0088'],
    ['#FF0088', '#ff0088'],
    ['#ff008880', '#ff0088'],
    ['rgb(255 0 136)', '#ff0088'],
    ['rgba(255, 0, 136, .5)', '#ff0088'],
    ['rgb(100% 0% 53.3%)', '#ff0088'],
    ['hsl(328deg 100% 50%)', '#ff0088'],
    ['hsl(0.5turn, 100%, 50%)', '#00ffff'],
    ['oklch(62.8% 0.2577 29.23)', '#ff0000'],
    ['hsl(-120 100% 50%)', '#0000ff'],
    ['hsl(-180deg 100% 50%)', '#00ffff'],
    ['oklch(1 0 0)', '#ffffff'],
    ['RebeccaPurple', '#663399'],
  ])('%s reads as %s', (literal, hex) => {
    expect(toHex(parseColour(literal)!.rgb)).toBe(hex);
  });

  test('alpha is read and its text kept', () => {
    expect(parseColour('rgb(0 0 0 / 50%)')).toMatchObject({ alpha: 0.5, alphaText: '50%' });
    expect(parseColour('#0008')).toMatchObject({ alphaText: '8' });
    expect(parseColour('#000')!.alphaText).toBeNull();
  });

  test.each(['block', 'currentColor', '#ggg', '#12345', 'rgb(1 2)', 'rgb(1 2 3 / 4 / 5)', 'var(--x)', 'url(a.png)'])('%s is not a colour', (text) => {
    expect(parseColour(text)).toBeNull();
  });

  test('an unclosed function with a long run of spaces is refused in linear time', () => {
    const started = performance.now();
    expect(parseColour(`rgb(${' '.repeat(100_000)}x`)).toBeNull();
    expect(performance.now() - started).toBeLessThan(500);
  });

  test('an oklch colour outside sRGB says so', () => {
    expect(inSrgbGamut(parseColour('oklch(70% 0.4 150)')!.rgb)).toBe(false);
    expect(inSrgbGamut(parseColour('oklch(70% 0.1 150)')!.rgb)).toBe(true);
  });
});

describe('a picked colour is written in the literal\'s own syntax', () => {
  test.each([
    ['#f08', '#aabbcc', '#abc'],
    ['#f08', '#aabbcd', '#aabbcd'],
    ['#F08', '#aabbcc', '#ABC'],
    ['#ff008880', '#112233', '#11223380'],
    ['#f088', '#112233', '#1238'],
    ['#f088', '#112234', '#11223488'],
    ['rgb(255 0 136)', '#102030', 'rgb(16 32 48)'],
    ['rgba(255, 0, 136, .5)', '#102030', 'rgba(16, 32, 48, .5)'],
    ['rgb(100% 0% 0% / 25%)', '#ff8000', 'rgb(100% 50.2% 0% / 25%)'],
    ['hsl(328deg 100% 50%)', '#00ff00', 'hsl(120deg 100% 50%)'],
    ['hsla(328, 100%, 50%, 0.3)', '#808080', 'hsla(0, 0%, 50.2%, 0.3)'],
    ['hsl(0.1turn 50% 50%)', '#00ffff', 'hsl(0.5turn 100% 50%)'],
    ['hsl(120 50 50)', '#00ff00', 'hsl(120 100 50)'],
    ['oklch(70% 0.1 200)', '#ff0000', 'oklch(62.8% 0.2577 29.23)'],
    ['oklch(0.7 0.1 200deg / .8)', '#ffffff', 'oklch(1 0 0deg / .8)'],
    ['red', '#663399', 'rebeccapurple'],
    ['grey', '#808080', 'grey'],
    ['red', '#123456', '#123456'],
  ])('%s picked as %s is %s', (literal, hex, written) => {
    expect(rewrite(literal, hex)).toBe(written);
  });
});

describe('contrastRatio', () => {
  test('black on white is 21:1 and white on white 1:1', () => {
    expect(contrastRatio(parseColour('#000')!, parseColour('#fff')!.rgb)).toBeCloseTo(21, 5);
    expect(contrastRatio(parseColour('white')!, parseColour('#fff')!.rgb)).toBeCloseTo(1, 5);
  });

  test('translucent text is composited over the background first', () => {
    const half = contrastRatio(parseColour('rgb(0 0 0 / .5)')!, parseColour('#fff')!.rgb);
    expect(half).toBeGreaterThan(3.9);
    expect(half).toBeLessThan(4.0);
  });

  test('#777 on white is just under AA body text', () => {
    expect(contrastRatio(parseColour('#777')!, parseColour('#fff')!.rgb)).toBeCloseTo(4.48, 2);
  });
});

describe('rgbToOklch / oklchToRgb', () => {
  test('round-trip representative colours to within one 8-bit step', () => {
    for (const hex of ['#2d5a2d', '#f4f1ec', '#242018', '#ff0000', '#808080']) {
      const rgb = parseColour(hex)!.rgb;
      const { l, c, h } = rgbToOklch(rgb);
      expect(toHex(oklchToRgb(l, c, h))).toBe(hex);
    }
  });

  test('white and black anchor lightness', () => {
    expect(rgbToOklch(parseColour('#fff')!.rgb).l).toBeCloseTo(1, 3);
    expect(rgbToOklch(parseColour('#000')!.rgb).l).toBeCloseTo(0, 3);
  });
});
