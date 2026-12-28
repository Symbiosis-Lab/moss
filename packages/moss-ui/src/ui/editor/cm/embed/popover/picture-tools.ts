// Which tools a picture's popover carries: resize where the author's width changes the page, crop where the
// build reads the picture's framing and a frame of the page cuts it. Both are decided from facts about the
// picture (how it is spelled and where it stands), checked against the built page by picture-tools.test.ts.

import { syntaxTree } from '@codemirror/language';
import type { EditorState } from '@codemirror/state';
import { flattenBlocks, shortcodeBlocksIn } from '@symbiosis-lab/moss-syntax/cm6';
import { pictureAt } from './picture-body';

export type Spelling = 'wiki' | 'markdown' | 'attr';
/** The block a picture is drawn in. A nameless `:::` wrapper and plain text are the same: `text`. */
export type Place = 'text' | 'callout' | 'grid' | 'gallery' | 'hero';
/** What else its paragraph holds: nothing, other pictures only, or words. */
export type Shares = 'alone' | 'pictures' | 'words';

/** `afterPath`: a markdown picture already has settings after its path, which win over any written between the brackets. */
export interface PictureFacts { spelling: Spelling; linked: boolean; place: Place; shares: Shares; afterPath?: true }
export interface PictureTools { resize: boolean; crop: boolean }

/** Whether the build lays the picture out at the width the author writes after its pipe. */
function widthApplies({ spelling, linked, place, shares }: PictureFacts): boolean {
  if (spelling === 'attr' || place === 'hero' || place === 'gallery' || shares === 'words') return false;
  // The build reads a linked wikilink picture's extra pipe parts only in a grid cell; elsewhere it prints the line as text.
  if (spelling === 'wiki' && linked) return place === 'grid';
  // A callout's width is read for a wikilink picture and ignored for a markdown one.
  if (place === 'callout') return spelling === 'wiki';
  return true;
}

/** Whether the build reads the picture's framing words from this spelling in this place. */
function framingRead({ spelling, linked, place, shares, afterPath }: PictureFacts): boolean {
  if (spelling === 'attr') return true;
  if (afterPath) return false;
  if (spelling === 'wiki' && (shares === 'words' || (linked && (place !== 'grid')))) return false;
  if (linked && place === 'gallery') return false;
  // Between the brackets of a plain markdown picture the gallery keeps the words as alt text; the hero reads them.
  return !(spelling === 'markdown' && !linked && place === 'gallery');
}

/** `frames` is how many frames the page draws the picture in (the engine's report): a picture in none is never cropped. */
export function toolsFor(facts: PictureFacts, frames: number): PictureTools {
  return { resize: widthApplies(facts), crop: frames > 0 && framingRead(facts) };
}

const PICTURE = /!\[\[[^\]]*\]\]|!\[[^\]]*\]\([^)]*\)/g;
const FENCE = /^\s*:{3,}/;
const stripQuote = (s: string) => s.replace(/^(\s*>\s?)+/, '');
/** A line that holds pictures and their links, and nothing else. */
const picturesOnly = (s: string) => stripQuote(s).replace(PICTURE, '').replace(/\]\([^)]*\)|[[\s]/g, '') === '';

/** The facts of the picture or picture attribute at `pos`, or null where there is none. */
export function factsAt(state: EditorState, pos: number): PictureFacts | null {
  const found = pictureAt(state, pos);
  if (!found) return null;
  const doc = state.doc;
  const line = doc.lineAt(found.from);
  const text = doc.sliceString(found.from, found.to);
  const spelling: Spelling = text.startsWith('![[') ? 'wiki' : text.startsWith('![') ? 'markdown' : 'attr';
  const linked = spelling !== 'attr' && doc.sliceString(Math.max(line.from, found.from - 1), found.from) === '[' && doc.sliceString(found.to, found.to + 2) === '](';

  // The innermost paired block around the picture (the editor's own pairing, so a fence shown in a code block is not one).
  const enclosing = flattenBlocks(shortcodeBlocksIn(state, syntaxTree(state))).filter((b) => b.from <= found.from && found.to <= b.to).pop();
  let place: Place = enclosing && ['hero', 'gallery', 'grid'].includes(enclosing.name) ? (enclosing.name as Place) : 'text';
  if (spelling !== 'attr' && place === 'text' && /^\s*>/.test(line.text)) place = 'callout';

  // The paragraph around the line: up to a blank line, a fence or a cell break.
  const edge = (s: string) => !s.trim() || FENCE.test(s) || /^(#|\[!)/.test(stripQuote(s)) || /^\s*\+{3}\s*$/.test(s) || (place === 'callout' && !stripQuote(s).trim());
  const rest: string[] = [];
  for (let n = line.number - 1; n >= 1 && !edge(doc.line(n).text); n--) rest.push(doc.line(n).text);
  for (let n = line.number + 1; n <= doc.lines && !edge(doc.line(n).text); n++) rest.push(doc.line(n).text);
  const own = line.text.slice(0, found.from - line.from).replace(/^(\s*>\s?)+/, '').replace(/\[$/, '') + line.text.slice(found.to - line.from).replace(/^\]\([^)]*\)/, '');
  const shares: Shares = spelling === 'attr' ? 'alone'
    : own.trim() !== '' || rest.some((s) => !picturesOnly(s)) ? 'words'
      : rest.length ? 'pictures' : 'alone';
  return { spelling, linked, place, shares, ...(spelling === 'markdown' && /\]\((?:(?!\s["'])[^)|])*\|/.test(text) && { afterPath: true as const }) };
}
