// The margin tile of an embed alone on its line: the hung `!` drawn as a 24 px box (cm-markdown-style.css), a small
// derivative of the picture or an icon of its kind. The `!` stays in the text under it. Decorations stay a function of the
// document and this module's probe results; a picture is requested only once its tile scrolls into view.

import { Facet, StateEffect, type EditorState, type Extension } from '@codemirror/state';
import { EditorView, ViewPlugin } from '@codemirror/view';
import { t } from '../../../i18n/index';
import type { ResolveImageFn } from '../../cm-block-embed-widgets';
import type { ResolveEmbedFn } from '../../cm-block-embeds';
import { blockEmbedOnLine } from './embed-lines';
import { refsResolvedEffect } from '../../cm-reference-resolver';

export type TileKind = 'picture' | 'video' | 'audio' | 'pdf' | 'page' | 'folder' | 'app' | 'model' | 'external' | 'missing' | 'unreadable';

/** What a tile shows: an icon of `kind`, or `thumb` (the URL of a small derivative) once it has loaded. */
export interface Tile { kind: TileKind; thumb?: string }
export type TileOf = (target: string) => Tile;

const KIND_OF: Record<string, TileKind> = {
  image: 'picture', video: 'video', audio: 'audio', pdf: 'pdf', iframe: 'app', model: 'model',
  'folder-listing': 'folder', 'folder-index-iframe': 'folder', external: 'external',
  'not-found': 'missing', ambiguous: 'missing', moved: 'missing',
};

/** A thumbnail is only ever a built rung of 48 px or more (two device pixels per tile pixel), or an original no wider than `SMALL`: never a photograph decoded down to 24 px. */
const WANTS = 48, SMALL = 256;

function derivative(img: NonNullable<ReturnType<ResolveImageFn>>): string | undefined {
  const rungs = (img.srcset ?? '').split(',').map((c) => c.trim().split(/\s+/)).filter(([url, w]) => /^\d+w$/.test(w ?? '') && !url.includes('?original')).map(([url, w]) => ({ url, w: parseInt(w) }));
  const fit = rungs.filter((r) => r.w >= WANTS).sort((a, b) => a.w - b.w)[0];
  if (fit) return fit.url;
  return img.width && img.width <= SMALL ? img.url : undefined;
}

/** The tile of the embed whose target is `target`, from the reference cache's answers. */
export function tileFor(target: string, resolveImage: ResolveImageFn | undefined, resolveEmbed: ResolveEmbedFn | undefined): Tile {
  const classified = resolveEmbed?.(target);
  const img = classified && classified.kind !== 'image' ? undefined : resolveImage?.(target);
  if (img) return { kind: 'picture', thumb: derivative(img) };
  return { kind: classified ? KIND_OF[classified.kind] ?? 'page' : 'page' };
}

const tileOfFacet = Facet.define<TileOf, TileOf | null>({ combine: (v) => v[0] ?? null });

/** A thumbnail has been asked for and answered. */
const probed = StateEffect.define<string>();
const answers = new Map<string, 'ok' | 'bad'>();
const asked = new Set<string>();

/** True when a transaction changed what a tile shows without changing the document: a thumbnail's answer, or the reference cache's. */
export const tilesChanged = (effects: readonly StateEffect<unknown>[]): boolean => effects.some((e) => e.is(probed) || e.is(refsResolvedEffect));

/** The attributes of the `!` hang of an embed alone on its line: a named button that is also the line's grip. */
export function tileAttributes(state: EditorState, pos: number): Record<string, string> {
  const embed = blockEmbedOnLine(state, pos);
  const tile = embed && state.facet(tileOfFacet)?.(embed.parts.target);
  if (!embed || !tile) return {};
  let kind = tile.kind, thumb: string | undefined;
  if (tile.thumb) {
    const answer = answers.get(tile.thumb);
    if (answer === 'bad') kind = 'unreadable';
    else thumb = tile.thumb;
  }
  return {
    class: 'cm-tile',
    role: 'button',
    'aria-label': t('tile.show', { name: embed.parts.target }),
    'data-tile': kind,
    ...(thumb && answers.get(thumb) === 'ok' ? { style: `--tile-img:url("${thumb}")`, 'data-tile-img': '' } : thumb && { 'data-thumb': thumb }),
  };
}

/** Asks for each thumbnail once its tile is on screen, and says what came back. */
const probeView = ViewPlugin.fromClass(class {
  private readonly seen: IntersectionObserver | null;
  constructor(private readonly view: EditorView) {
    this.seen = typeof IntersectionObserver === 'undefined' ? null : new IntersectionObserver((entries) => {
      for (const e of entries) if (e.isIntersecting) { this.seen!.unobserve(e.target); this.probe((e.target as HTMLElement).dataset.thumb); }
    });
    this.watch();
  }
  update() { this.watch(); }
  private watch() { for (const el of this.view.dom.querySelectorAll<HTMLElement>('.cm-tile[data-thumb]')) this.seen?.observe(el); }
  private probe(url: string | undefined) {
    if (!url || asked.has(url)) return;
    asked.add(url);
    const img = new Image();
    img.decoding = 'async';
    const answer = (a: 'ok' | 'bad') => () => { answers.set(url, a); if (this.view.dom.isConnected) this.view.dispatch({ effects: probed.of(url) }); };
    img.onload = answer('ok');
    img.onerror = answer('bad');
    img.src = url;
  }
  destroy() { this.seen?.disconnect(); }
});

export function embedTilesExtension(opts: { resolveImage?: ResolveImageFn; resolveEmbed?: ResolveEmbedFn }): Extension {
  return [tileOfFacet.of((target) => tileFor(target, opts.resolveImage, opts.resolveEmbed)), probeView];
}
