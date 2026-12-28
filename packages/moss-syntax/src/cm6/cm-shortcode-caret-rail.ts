/**
 * The rail of the innermost block around the caret, in the accent colour. A
 * colour only: it adds a class and one custom property to the lines of that
 * block, drawn by the stylesheet on the rail that is already there, so the
 * layout and the text stay a function of the document.
 */

import { Decoration, EditorView } from '@codemirror/view';
import type { DecorationSet } from '@codemirror/view';
import { RangeSetBuilder, StateField, type EditorState, type Extension } from '@codemirror/state';
import { blockLineStarts, collectShortcodeBlocks, flattenBlocks, shortcodeBlockField, type ShortcodeBlockInfo } from './cm-shortcode-block.js';

/** The innermost paired block whose lines hold the caret, or null. */
function blockAroundCaret(state: EditorState): ShortcodeBlockInfo | null {
  const head = state.selection.main.head;
  let found: ShortcodeBlockInfo | null = null;
  for (const b of flattenBlocks(collectShortcodeBlocks(state))) {
    if (b.from <= head && head <= b.to && (!found || b.depth > found.depth)) found = b;
  }
  return found;
}

function build(state: EditorState): DecorationSet {
  const block = blockAroundCaret(state);
  const builder = new RangeSetBuilder<Decoration>();
  if (!block) return builder.finish();
  const mark = Decoration.line({ class: 'cm-sc-here', attributes: { style: `--sc-here:${block.depth}` } });
  for (const from of blockLineStarts(state, block)) builder.add(from, from, mark);
  return builder.finish();
}

const caretRailField = StateField.define<DecorationSet>({
  create: build,
  update(value, tr) {
    const pairs = tr.state.field(shortcodeBlockField) !== tr.startState.field(shortcodeBlockField);
    return tr.docChanged || tr.selection || pairs ? build(tr.state) : value;
  },
  provide: (f) => EditorView.decorations.from(f),
});

/** Needs `shortcodeBlockField` installed before it. */
export const shortcodeCaretRail: Extension = caretRailField;
