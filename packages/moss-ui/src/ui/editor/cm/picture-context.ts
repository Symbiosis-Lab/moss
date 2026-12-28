/** What the caret is on, read once for the hero instruments: the hero it is in (if any) and whether it is on the hero's opening line. */

import { syntaxTree } from '@codemirror/language';
import { StateField, type EditorState } from '@codemirror/state';
import { collectShortcodeBlocks, flattenBlocks, shortcodeBlockField } from '@symbiosis-lab/moss-syntax/cm6';

export interface PictureAtCaret {
  /** The line the enclosing hero's fence opens on, or null outside a hero. */
  heroLine: number | null;
  /** The line the preview names the hero by: its fence line. */
  frameLine: number;
  opener: boolean;
}

function pictureAtCaret(state: EditorState): PictureAtCaret | null {
  const line = state.doc.lineAt(state.selection.main.head);
  const hero = flattenBlocks(collectShortcodeBlocks(state))
    .filter((b) => b.name === 'hero' && b.from <= line.from && line.to <= b.to)
    .at(-1);
  const heroLine = hero ? state.doc.lineAt(hero.from).number : null;
  const opener = heroLine === line.number;
  return opener ? { heroLine, frameLine: line.number, opener } : null;
}

export const pictureAtCaretField = StateField.define<PictureAtCaret | null>({
  create: pictureAtCaret,
  provide: () => shortcodeBlockField,
  // The hero around the caret is read off the syntax tree, which can finish parsing after the caret is placed.
  update: (value, tr) => (tr.docChanged || tr.selection || syntaxTree(tr.state) !== syntaxTree(tr.startState) ? pictureAtCaret(tr.state) : value),
});
