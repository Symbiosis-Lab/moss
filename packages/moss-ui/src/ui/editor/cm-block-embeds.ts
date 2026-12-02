// Block embeds: the picture or player drawn BELOW an embed's own source line.
//
// An embed alone on its line keeps its source line as visible text, and
// `buildBlockEmbedDecorations` places the rendered block after it. A page or folder
// embed is only that line of text: what it brings in is shown elsewhere, never drawn
// under it. The widget classes the decorations place live in `cm-block-embed-widgets.ts`.

import { EditorState, StateField, type Extension } from '@codemirror/state';
import { Decoration, type DecorationSet, EditorView, type ViewUpdate } from '@codemirror/view';
import { syntaxTree } from '@codemirror/language';
import {
  embedParts, extractImageTargets, isEmbedNode, type EmbedParts,
  shortcodeBodyRanges, inShortcodeBody, shortcodeBlockField,
} from '@symbiosis-lab/moss-syntax/cm6';
import { blockEmbedsIn, blockEmbedOnLine, type BlockEmbed, type EmbedTreeNode } from './cm/embed/embed-lines';
import { refsResolvedEffect } from './cm-reference-resolver';
import { refreshEditorColumnWidth, sampleBlockChromeHeights, type MediaRowShape } from './block-row-height';
import {
  ImageBlockWidget, MediaEmbedBlockWidget,
  type ResolveImageFn, type SetImageWidthFn,
} from './cm-block-embed-widgets';

/** The picture drawn below the line that holds `pos`, or null when none is drawn there. */
export function drawnPictureBelow(view: EditorView, pos: number): HTMLElement | null {
  const line = view.state.doc.lineAt(pos);
  if (line.to < view.viewport.from || line.from > view.viewport.to) return null;
  const at = view.domAtPos(line.from).node;
  const lineEl = (at instanceof Element ? at : at.parentElement)?.closest('.cm-line');
  for (let el = lineEl?.nextElementSibling; el && !el.classList.contains('cm-line'); el = el.nextElementSibling) {
    const block = el.matches('.cm-lp-image-row') ? el.querySelector<HTMLElement>('.cm-lp-image-block') : null;
    if (block) return block;
  }
  return null;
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

// `ResolveImageFn` and `SetImageWidthFn` live with the widgets that take them
// (cm-block-embed-widgets.ts).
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
export type NavigateLinkFn = (href: string) => boolean;
export type CanFollowLinkFn = (href: string) => boolean;

/** Only a resolved video or audio file is drawn, as a player; every other kind is its source line alone. */
function playerKind(tag: ReferenceKindTag, src: string | undefined): MediaRowShape | null {
  return (tag === 'video' || tag === 'audio') && src ? tag : null;
}

/**
 * `buildBlockEmbedDecorations`' block-embed classify step, pulled out to ONE
 * statement. Ported verbatim from cm-live-preview.ts:172-190
 * (`EmbedTargetClassification`/`classifyEmbedTarget`).
 */
type EmbedTargetClassification =
  | { kind: 'media'; media: MediaRowShape; src: string }
  | { kind: 'image'; img: NonNullable<ReturnType<ResolveImageFn>> }
  | { kind: 'unrenderable' }
  | { kind: 'pending' };

function classifyEmbedTarget(
  target: string,
  resolveImage: ResolveImageFn | undefined,
  resolveEmbed: ResolveEmbedFn | undefined,
): EmbedTargetClassification {
  const classified = resolveEmbed?.(target);
  if (classified && classified.kind !== 'image') {
    const media = playerKind(classified.kind, classified.src);
    return media ? { kind: 'media', media, src: classified.src! } : { kind: 'unrenderable' };
  }
  const img = resolveImage?.(target);
  return img ? { kind: 'image', img } : { kind: 'pending' };
}

export interface BlockEmbedsOptions {
  resolveImage?: ResolveImageFn;
  onSetWidth?: SetImageWidthFn;
  resolveEmbed?: ResolveEmbedFn;
  navigateLink?: NavigateLinkFn;
  canFollowLink?: CanFollowLinkFn;
}

/**
 * Turn every block embed in `ranges` into its decoration: the widget is placed
 * after the line's end, `block: true, side: 1`, and the source line stays as text.
 */
export function buildBlockEmbedDecorations(
  state: EditorState,
  ranges: readonly { from: number; to: number }[],
  opts: BlockEmbedsOptions,
): DecorationSet {
  const decos: { from: number; to: number; deco: Decoration }[] = [];
  // Computed once per build, not per embed — `shortcodeBodyRanges` walks
  // the whole block tree (cm-live-preview.ts's own comment on this call).
  const fenceBodies = shortcodeBodyRanges(state);
  for (const { from, to } of ranges) {
    for (const b of blockEmbedsIn(state, from, to)) {
      const d = blockEmbedDecoration(state, b, opts, fenceBodies);
      if (d) decos.push(d);
    }
  }
  // A hero's `image=` is drawn like a fence cell's picture: small, below its line.
  for (const { from: at, target } of extractImageTargets(state).filter((t) => t.attr)) {
    const { to } = state.doc.lineAt(at);
    const img = opts.resolveImage?.(target);
    if (!img) continue;
    const widget = new ImageBlockWidget({ url: img.url, srcset: img.srcset, alt: '', intrinsicWidth: img.width, intrinsicHeight: img.height, intraLineOffset: 0, compact: true });
    decos.push({ from: to, to, deco: Decoration.widget({ widget, block: true, side: 1 }) });
  }
  return Decoration.set(decos.map((d) => d.deco.range(d.from, d.to)), true);
}

function blockEmbedDecoration(
  state: EditorState,
  b: BlockEmbed,
  opts: BlockEmbedsOptions,
  fenceBodies: ReturnType<typeof shortcodeBodyRanges>,
): { from: number; to: number; deco: Decoration } | null {
  const { target, alt, width: widthToken } = b.parts;
  const { line } = b;
  const intraLineOffset = b.from - line.from;

  // A `:::` fence body is STRUCTURE, not reading matter: a gallery or grid lists
  // one embed per cell, so a full picture below every source line would turn six
  // cells into six full-column photographs (~3000px against six lines). A picture
  // there is drawn small and a player not at all; the preview pane draws
  // them in their real layout.
  const structure = inShortcodeBody(fenceBodies, b.from);

  const classification = classifyEmbedTarget(target, opts.resolveImage, opts.resolveEmbed);
  // link/anchor/not-found/ambiguous, or not yet resolved: nothing to draw below.
  if (classification.kind === 'unrenderable' || classification.kind === 'pending') return null;
  if (structure && classification.kind === 'media') return null;
  const unit = b.unit;
  let widget: ImageBlockWidget | MediaEmbedBlockWidget;
  if (classification.kind === 'media') {
    widget = new MediaEmbedBlockWidget({
      kind: classification.media,
      target,
      intraLineOffset,
      onSetWidth: opts.onSetWidth ?? (() => {}),
      width: widthToken,
      src: classification.src,
    });
  } else {
    const { img } = classification;
    widget = new ImageBlockWidget({
      url: img.url,
      srcset: img.srcset,
      alt,
      intrinsicWidth: img.width,
      intrinsicHeight: img.height,
      intraLineOffset,
      width: widthToken,
      onSetWidth: opts.onSetWidth,
      link: unit && opts.canFollowLink?.(unit.href) ? { href: unit.href } : undefined,
      onNavigate: opts.navigateLink,
      compact: structure,
    });
  }
  // After the line's end, in the gap before the next line: the source line is
  // untouched, so the caret walks through every character of it.
  return { from: line.to, to: line.to, deco: Decoration.widget({ widget, block: true, side: 1 }) };
}

/**
 * The block embed widgets live in a `StateField`: CM6 forbids a block decoration
 * from a `ViewPlugin` ("Block decorations may not be specified via plugins").
 * It covers the whole document rather than the viewport, as a `StateField` never
 * sees `view.visibleRanges`.
 *
 * Composition guard: a `StateField`'s `update(value, tr)` never sees the view, so
 * it reads the transaction-level tag CM6 sets on a composition-driven edit
 * (`tr.isUserEvent('input.type.compose')`) and keeps the old set, mapped.
 */
export function blockEmbedsExtension(opts: BlockEmbedsOptions): Extension {
  const field = StateField.define<DecorationSet>({
    create(state) {
      return buildBlockEmbedDecorations(state, [{ from: 0, to: state.doc.length }], opts);
    },
    update(value, tr) {
      if (tr.isUserEvent('input.type.compose')) return value.map(tr.changes);
      const treeAdvanced = syntaxTree(tr.state) != syntaxTree(tr.startState);
      // refsResolvedEffect: the reference resolver's async batch lands with no
      // doc change of its own — without this, an embed stays classified
      // "pending" (raw) forever once resolveImage/resolveEmbed start returning
      // real data, since nothing else here would ever trigger a rebuild.
      const resolved = tr.effects.some((e) => e.is(refsResolvedEffect));
      if (!tr.docChanged && !treeAdvanced && !resolved) return value;
      return buildBlockEmbedDecorations(tr.state, [{ from: 0, to: tr.state.doc.length }], opts);
    },
    provide(f) { return EditorView.decorations.from(f); },
  });
  return [shortcodeBlockField,
    field,
    // [perf] On a geometry change (editor resize / divider drag — no state
    // transaction, so toDOM never re-runs), refresh the shared column-width
    // cache in the measure READ phase so off-viewport estimatedHeight tracks
    // the LIVE column: a stale cache re-anchors the scroll every frame, which
    // freezes image-heavy docs. sampleBlockChromeHeights rides
    // along under the same rule (block-row-height.ts). This is the one part
    // of the old inline ViewPlugin that stays a ViewPlugin: it dispatches no
    // decorations, only refreshes the shared cache, so the block-decoration
    // restriction above does not apply to it.
    EditorView.updateListener.of((update: ViewUpdate) => {
      if (update.geometryChanged) {
        update.view.requestMeasure({ read: (v) => {
          refreshEditorColumnWidth(v.contentDOM);
          sampleBlockChromeHeights(v.contentDOM);
        } });
      }
    }),
  ];
}
