// Where an embed sits in the text: the one enumerator of the embeds that are alone on their line,
// read by the block widgets (cm-block-embeds.ts), the margin hang (cm-hangs.ts) and the click and hover paths.

import type { EditorState } from '@codemirror/state';
import { syntaxTree } from '@codemirror/language';
import { embedParts, isEmbedNode, linkUnitOfEmbed, type EmbedParts } from '@symbiosis-lab/moss-syntax/cm6';

/** Structural slice of a Lezer SyntaxNode (matches `linkUnitOfEmbed`'s
 *  `TreeNode` parameter — `.parent`/`.getChild`, not just `.from`/`.to`). */
export interface EmbedTreeNode {
  name: string;
  from: number;
  to: number;
  parent: EmbedTreeNode | null;
  getChild(name: string): EmbedTreeNode | null;
}

/** An embed node's placement: its parts, the link it is the sole content of
 *  (`[![[x]]](url)` reads as one clickable unit), and whether nothing but
 *  whitespace shares its line outside that unit. */
interface EmbedSite {
  parts: EmbedParts;
  unit: ReturnType<typeof linkUnitOfEmbed>;
  line: { from: number; to: number };
  alone: boolean;
}

function embedSite(state: EditorState, node: Parameters<typeof embedParts>[0] & { node: unknown }): EmbedSite | null {
  const parts = embedParts(node, state.doc);
  if (!parts) return null;
  const line = state.doc.lineAt(node.from);
  const unit = linkUnitOfEmbed(node.node as EmbedTreeNode, state.doc);
  const unitFrom = unit ? unit.link.from : node.from;
  const unitTo = unit ? unit.link.to : node.to;
  const rest = state.doc.sliceString(line.from, unitFrom) + state.doc.sliceString(unitTo, line.to);
  return { parts, unit, line: { from: line.from, to: line.to }, alone: rest.trim() === '' };
}

/** An embed alone on its line: its source stays as text and `buildBlockEmbedDecorations`
 *  draws the picture/player as a block widget below the line. */
export interface BlockEmbed extends EmbedSite {
  /** The embed node's own span (the `![[…]]` / `![…](…)`, not the link around it). */
  from: number;
  to: number;
  treeNode: EmbedTreeNode;
}

export function blockEmbedsIn(state: EditorState, from: number, to: number): BlockEmbed[] {
  const out: BlockEmbed[] = [];
  syntaxTree(state).iterate({
    from, to,
    enter(node) {
      if (!isEmbedNode(node.name)) return;
      const site = embedSite(state, node);
      if (site?.alone) out.push({ ...site, from: node.from, to: node.to, treeNode: node.node as unknown as EmbedTreeNode });
      return false;
    },
  });
  return out;
}

/** The block embed whose line holds `pos` (the rendered block's own position is its line end). */
export function blockEmbedOnLine(state: EditorState, pos: number): BlockEmbed | null {
  const line = state.doc.lineAt(pos);
  return blockEmbedsIn(state, line.from, line.to)[0] ?? null;
}
