import { describe, test, expect } from 'vitest';
import { pictureFraming, pictureWithPosition, pictureWithWhole } from '../image-position';

// Each spelling of a picture, plain and linked, with a caption and a width already on it: the framing
// is written into its own `|` part inside the brackets, read back, and nothing else changes.
const SPELLINGS: [string, string][] = [
  ['wikilink', '![[p.png|a caption|300]]'],
  ['wikilink, linked', '[![[p.png|a caption|300]]](/about/)'],
  ['markdown', '![a caption|300](p.png)'],
  ['markdown, linked', '[![a caption|300](p.png)](/about/)'],
  ['wikilink, bare', '![[p.png]]'],
  ['markdown, bare', '![](p.png)'],
];

describe('writing a picture\'s framing keeps its spelling, caption, width and link', () => {
  test.each(SPELLINGS)('%s', (_name, line) => {
    // The popover writes over the embed's own span, never the link around it.
    const at = line.indexOf('!');
    const md = line.slice(at, line.length - (line.length - at - (line.slice(at).match(/^!\[\[[^\]]*\]\]|^!\[[^\]]*\]\([^)]*\)/)![0].length)));
    const around = (inner: string) => line.slice(0, at) + inner + line.slice(at + md.length);
    const word = 'focus:20%,30%,40%,50%';
    const written = pictureWithPosition(md, word);
    expect(around(written).replace(`|${word}`, '')).toBe(line);
    expect(pictureFraming(written).word).toBe(word);
    // The framing is its own part; the rest of the line is byte for byte what it was.
    expect(written.replace(`|${word}`, '')).toBe(md);
    expect(written).not.toContain(`${word} `);
    // Written again it replaces, never stacks.
    expect(pictureWithPosition(written, 'focus:1%,2%,3%,4%').match(/focus:/g)).toHaveLength(1);
    const whole = pictureWithWhole(written, true);
    expect(pictureFraming(whole)).toEqual({ word, whole: true });
    expect(pictureWithWhole(whole, false)).toBe(written);
  });
});
