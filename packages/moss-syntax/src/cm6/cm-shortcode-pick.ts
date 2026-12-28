/**
 * A block selected whole, from its opening fence line to its closing fence line,
 * is one highlight: every line of it gets `cm-sc-picked` and the stylesheet
 * paints one rectangle from the block's own rail (cm-shortcode-block.css), while
 * the editor takes `cm-sc-block-picked` so the selection's own rectangles are not
 * drawn over it. The selection itself is untouched, so Backspace, cut and copy act
 * on whole lines from fence to fence. Its own extension: the block field is not
 * rebuilt when the selection moves.
 */

import { Decoration, EditorView } from '@codemirror/view';
import type { DecorationSet } from '@codemirror/view';
import { RangeSetBuilder, StateField, type EditorState, type Extension } from '@codemirror/state';
import { blockLineStarts, collectShortcodeBlocks, flattenBlocks, shortcodeBlockField, type ShortcodeBlockInfo } from './cm-shortcode-block.js';

/** The paired block the one selection covers exactly, whole lines from its opening fence to its closing fence. */
function blockSelected(state: EditorState): ShortcodeBlockInfo | null {
  if (state.selection.ranges.length !== 1) return null;
  const { from, to } = state.selection.main;
  return flattenBlocks(collectShortcodeBlocks(state)).find((b) => b.from === from && state.doc.lineAt(b.closeFrom).to === to) ?? null;
}

function build(state: EditorState): DecorationSet {
  const block = blockSelected(state);
  const builder = new RangeSetBuilder<Decoration>();
  if (!block) return builder.finish();
  const mark = Decoration.line({ class: 'cm-sc-picked', attributes: { style: `--sc-pick:${block.depth}` } });
  for (const from of blockLineStarts(state, block)) builder.add(from, from, mark);
  return builder.finish();
}

const pickField = StateField.define<DecorationSet>({
  create: build,
  update(value, tr) {
    const pairs = tr.state.field(shortcodeBlockField) !== tr.startState.field(shortcodeBlockField);
    return tr.docChanged || tr.selection || pairs ? build(tr.state) : value;
  },
  provide: (f) => [
    EditorView.decorations.from(f),
    EditorView.editorAttributes.from(f, (set): Record<string, string> => (set.size ? { class: 'cm-sc-block-picked' } : {})),
  ],
});

/** Needs `shortcodeBlockField` installed before it. */
export const shortcodePick: Extension = pickField;
