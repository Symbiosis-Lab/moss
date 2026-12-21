import { describe, test, expect, afterEach } from 'vitest';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { forceParsing } from '@codemirror/language';
import { markdown } from '@codemirror/lang-markdown';
import { EditorView } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { shortcodeBlockConfig, wikilinkConfig } from '@symbiosis-lab/moss-syntax';
import { shortcodeBlockField } from '@symbiosis-lab/moss-syntax/cm6';
import { factsAt, toolsFor, type PictureFacts } from '../picture-tools';

// Every spelling of a picture in every place, with what the build did with a width (`|40%`) and with framing
// (`|focus:10%,20%,30%,40%`) written into it, measured on built pages. `width` and `framing` say that the
// built page changed; `facts` are what the editor reads from the line. When MOSS_BIN is set the second block
// builds the same pages and compares, so the table cannot drift from the build.
interface Row { name: string; place: string; pic: (p: string, extra: string) => string; width: boolean; framing: boolean; facts: PictureFacts }
const link = (s: string) => `[${s}](/about/)`;
const SPELL: Record<string, (file: string, extra: string) => string> = {
  wiki: (f, x) => `![[${f}${x}]]`,
  md: (f, x) => `![alt text${x}](${f})`,
  'wiki-link': (f, x) => link(`![[${f}|alt text${x}]]`),
  'md-link': (f, x) => link(`![alt text${x}](${f})`),
};
const PLACES: Record<string, (pic: string) => string> = {
  text: (p) => p,
  wrapper: (p) => `::: {.box}\n${p}\n:::`,
  callout: (p) => `> [!note]\n> ${p}`,
  grid: (p) => `:::grid 2\n${p}\n+++\nCell.\n:::`,
  gallery: (p) => `:::gallery\n${p}\n:::`,
  hero: (p) => `:::hero\n${p}\n# Title\n:::`,
};
const inline = (p: string) => `Words before ${p} and after.`;
const F = (spelling: PictureFacts['spelling'], linked: boolean, place: PictureFacts['place'], shares: PictureFacts['shares']): PictureFacts => ({ spelling, linked, place, shares });

const ROWS: Row[] = [];
function add(placeName: string, spell: string, shared: 'alone' | 'words', width: boolean, framing: boolean) {
  const place = placeName === 'wrapper' ? 'text' : placeName;
  const facts = F(spell.startsWith('wiki') ? 'wiki' : 'markdown', spell.endsWith('link'), place as PictureFacts['place'], shared);
  ROWS.push({ name: `${placeName} ${shared} ${spell}`, place: placeName, pic: (p, x) => (shared === 'words' ? inline(SPELL[spell](p, x)) : SPELL[spell](p, x)), width, framing, facts });
}
// [alone: width, framing] then [with words: width, framing], per spelling: wiki, md, wiki-link, md-link.
const MEASURED: Record<string, [boolean, boolean][]> = {
  text: [[true, true], [true, true], [false, false], [true, true], [false, false], [false, true], [false, false], [false, true]],
  callout: [[true, true], [false, true], [false, false], [false, true], [false, false], [false, true], [false, false], [false, true]],
  grid: [[true, true], [true, true], [true, true], [true, true], [false, false], [false, true], [false, false], [false, true]],
};
MEASURED.wrapper = MEASURED.text;
for (const [placeName, m] of Object.entries(MEASURED)) {
  ['wiki', 'md', 'wiki-link', 'md-link'].forEach((spell, i) => {
    add(placeName, spell, 'alone', m[i][0], m[i][1]);
    add(placeName, spell, 'words', m[4 + i][0], m[4 + i][1]);
  });
}
// A hero and a gallery fence never take a width; a gallery's markdown picture keeps the words as alt text, a hero's reads them.
for (const [placeName, measured] of [['hero', [true, true, false, true]], ['gallery', [true, false, false, false]]] as const) {
  ['wiki', 'md', 'wiki-link', 'md-link'].forEach((spell, i) => add(placeName, spell, 'alone', false, measured[i]));
}

let view: EditorView;
afterEach(() => view?.destroy());
function factsOfDoc(doc: string, at = '!['): PictureFacts | null {
  view = new EditorView({ state: EditorState.create({ doc, extensions: [shortcodeBlockField, markdown({ extensions: [shortcodeBlockConfig, wikilinkConfig] })] }), parent: document.body });
  forceParsing(view, doc.length, 5000);
  return factsAt(view.state, doc.indexOf(at));
}

describe('the tools a picture gets follow what the build does with its width and framing', () => {
  test.each(ROWS.filter((r) => !(r.place === 'gallery' && r.name.endsWith('md-link'))))('$name', (r) => {
    const doc = `Intro.\n\n${PLACES[r.place](r.pic('p001.png', ''))}\n\nOutro.\n`;
    expect(factsOfDoc(doc)).toEqual(r.facts);
    expect(toolsFor(r.facts, 1)).toEqual({ resize: r.width, crop: r.framing });
    expect(toolsFor(r.facts, 0).crop).toBe(false);
  });

  test('a fence line shown inside a code block is not a block the picture stands in', () => {
    expect(factsOfDoc('```\n:::grid 2\n```\n\n![[a.png]]\n')).toEqual(F('wiki', false, 'text', 'alone'));
  });

  test('a picture shown alongside other pictures only takes a width, as one alone does', () => {
    expect(factsOfDoc('Intro.\n\n![](a.png)\n![](b.png)\n')).toEqual(F('markdown', false, 'text', 'pictures'));
    expect(toolsFor(F('markdown', false, 'text', 'pictures'), 0).resize).toBe(true);
  });

  test('a pipe in a quoted title is not settings after the path; one after the path still is', () => {
    expect(factsOfDoc('Intro.\n\n![A](c.png "x | y")\n')?.afterPath).toBeUndefined();
    expect(factsOfDoc("Intro.\n\n![A](c.png 'x | y')\n")?.afterPath).toBeUndefined();
    expect(factsOfDoc('Intro.\n\n![A](c.png|cover)\n')?.afterPath).toBe(true);
  });

  test('a quote opens a title only after a space: an apostrophe in a file name is part of the path', () => {
    expect(factsOfDoc("Intro.\n\n![A](dad's.png|cover)\n")?.afterPath).toBe(true);
    expect(factsOfDoc('Intro.\n\n![A](dad\'s.png "x | y")\n')?.afterPath).toBeUndefined();
  });

  test("a hero's image attribute is cropped and never given a width", () => {
    expect(factsOfDoc(':::hero {image=a.png}\n# T\n:::\n', 'image=')).toEqual(F('attr', false, 'hero', 'alone'));
    expect(toolsFor(F('attr', false, 'hero', 'alone'), 2)).toEqual({ resize: false, crop: true });
  });
});

const MOSS_BIN = process.env.MOSS_BIN;
describe.skipIf(!MOSS_BIN)('the table against built pages', () => {
  const dirs: string[] = [];
  afterEach(() => { for (const d of dirs.splice(0)) rmSync(d, { recursive: true, force: true }); });
  const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
  function built(extra: string): string[] {
    const dir = mkdtempSync(join(tmpdir(), 'picture-tools-'));
    dirs.push(dir);
    writeFileSync(join(dir, 'about.md'), 'About.\n');
    ROWS.forEach((r, i) => {
      writeFileSync(join(dir, `p${i}.png`), PNG);
      writeFileSync(join(dir, `r${i}.md`), `---\ntitle: r${i}\n---\n\n${PLACES[r.place](r.pic(`p${i}.png`, extra))}\n`);
    });
    const ran = spawnSync(MOSS_BIN!, ['build', '.', '--no-plugins'], { cwd: dir, encoding: 'utf8' });
    const root = /Output: (.*)/.exec(`${ran.stdout}${ran.stderr}`)![1].trim();
    return ROWS.map((_, i) => readFileSync(join(root, `r${i}`, 'index.html'), 'utf8').replace(/url\(data:[^)]*\)/g, ''));
  }
  test('width and framing change the built picture exactly where the table says', () => {
    const base = built(''), wide = built('|40%'), framed = built('|focus:10%,20%,30%,40%');
    const got: unknown[] = [], want: unknown[] = [];
    ROWS.forEach((r, i) => {
      const changed = (v: string[]) => v[i] !== base[i] && v[i].includes(`p${i}.`) && !/!\[\[|\]\]/.test(v[i].replace(base[i], ''));
      const pic = (page: string) => { const h = page.slice(page.indexOf('<body')); return h.slice(Math.max(0, h.indexOf(`p${i}.`) - 300), h.indexOf(`p${i}.`) + 700).replace(/p\d+\./g, 'p.'); };
      const sized = /width:40%|data-pictures="sized"|<figure[^>]*style="width/.test(pic(wide[i])) && pic(wide[i]) !== pic(base[i]);
      const cropped = /--moss-at|object-position/.test(pic(framed[i]));
      got.push({ row: r.name, width: sized && changed(wide), framing: cropped });
      want.push({ row: r.name, width: r.width, framing: r.framing });
    });
    expect(got).toEqual(want);
  }, 300000);
});
