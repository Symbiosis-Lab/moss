// Where an embed sits in the text: the one enumerator of the embeds that are alone on their line,
// read by the margin hang (cm-hangs.ts), the tiles and the click and hover paths.

import type { EditorState } from '@codemirror/state';
import { syntaxTree } from '@codemirror/language';
import { embedParts, isEmbedNode, linkUnitOfEmbed, widthFromPipe, type EmbedParts } from '@symbiosis-lab/moss-syntax/cm6';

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

/** An embed alone on its line: its source is the whole line, and its tile is the margin hang. */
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

/** A `|` segment that is an option, not words: a width, `whole` or a `key:value` token. */
const isOption = (seg: string): boolean => !!widthFromPipe(seg) || /^\s*whole\s*$/i.test(seg) || /^\s*[a-z-]+:\S/i.test(seg);

/** The embed as a link to the same target: the author's label kept, its options dropped, and a markdown image with no label named by its target's file (`![[a|60%]]` is `[[a]]`, `![](a.pdf)` is `[a.pdf](a.pdf)`). */
export function embedAsLink(doc: EditorState['doc'], b: BlockEmbed): string {
  const { parts } = b;
  const label = (parts.syntax === 'wikilink-embed' ? parts.pothole ?? '' : /^!\[([^\]]*)\]/.exec(doc.sliceString(b.from, b.to))?.[1] ?? '')
    .split('|').filter((seg) => !isOption(seg)).join('|').trim();
  if (parts.syntax === 'wikilink-embed') return `[[${parts.target}${label ? `|${label}` : ''}]]`;
  return doc.sliceString(b.from + 1, b.to).replace(/^\[[^\]]*\]/, `[${label || parts.target.split('/').pop()}]`);
}

/** The embed a caret or hover at `pos` is on, Any position of a block embed's line counts; an inline embed counts over any of its own characters, either edge included. An inline picture is only its source text: nothing is drawn for it, so this is how the reference card finds it. */
export function embedAt(state: EditorState, pos: number): { from: number; to: number; inline: boolean; parts: EmbedParts } | null {
  const block = blockEmbedOnLine(state, pos);
  if (block) return { from: block.from, to: block.to, inline: false, parts: block.parts };
  for (const side of [1, -1] as const) {
    for (let node: EmbedTreeNode | null = syntaxTree(state).resolveInner(pos, side) as unknown as EmbedTreeNode | null; node; node = node.parent) {
      if (!isEmbedNode(node.name)) continue;
      const parts = embedParts(node as unknown as Parameters<typeof embedParts>[0], state.doc);
      if (parts) return { from: node.from, to: node.to, inline: true, parts };
    }
  }
  return null;
}

/** The discriminant tag of `ReferenceKind` (e.g. `"image"`, `"folder-index-iframe"`),
 *  spelled out as a string union. */
type ReferenceKindTag =
  | 'link' | 'image' | 'iframe' | 'pdf' | 'video' | 'audio' | 'model'
  | 'folder-listing' | 'folder-index-iframe' | 'transclusion' | 'notebook' | 'table'
  | 'external' | 'anchor' | 'ambiguous' | 'not-found' | 'moved';
export type ResolveEmbedFn = (target: string) => {
  kind: ReferenceKindTag;
  src?: string;
} | undefined;

export type ResolveImageFn = (target: string) => {
  url: string;
  srcset?: string;
  width?: number;
  height?: number;
} | undefined;
