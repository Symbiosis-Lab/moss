// The embed popover: what an embed brings in, in the popover shell (popover-shell.ts).
// This file knows embeds: which body a resolved target gets, and how a body is opened.
// The doors that open it (the margin grip, Cmd-hover, a key) call `openEmbedPopover`.

import { EditorView } from '@codemirror/view';
import { Facet, type Extension } from '@codemirror/state';
import { embedAt } from '../../../cm-block-embeds';
import { buildHoverDom, type AssetReferenceEnvelope } from '../../../asset-preview';
import { closeCard } from '../../../cm-reference-card';
import { t } from '../../../../i18n/index';
import { openPopover, popoverBodies, popoverShellExtension, type PopoverBody, type PopoverTarget } from './popover-shell';

/** The embed's resolution, as the reference cache holds it. */
export interface EmbedPopoverDeps {
  resolved: { get(text: string, isEmbed: boolean): AssetReferenceEnvelope | undefined };
  /** Opens the original (what Cmd-click does). */
  open(target: string): void;
}

export const embedPopoverDeps = Facet.define<EmbedPopoverDeps, EmbedPopoverDeps | null>({ combine: (all) => all[0] ?? null });

/** A resolved target's kind: the body it gets, and the word beside its name. Targets that resolve to no object (missing, ambiguous, an anchor) have none. */
const KINDS: Record<string, { body: string; label: Parameters<typeof t>[0] } | undefined> = {
  image: { body: 'file', label: 'popover.kind.picture' },
  video: { body: 'file', label: 'popover.kind.file' },
  audio: { body: 'file', label: 'popover.kind.file' },
  notebook: { body: 'file', label: 'popover.kind.file' },
  table: { body: 'file', label: 'popover.kind.file' },
  pdf: { body: 'file', label: 'popover.kind.pdf' },
  iframe: { body: 'file', label: 'popover.kind.html' },
  'folder-index-iframe': { body: 'file', label: 'popover.kind.app' },
  external: { body: 'file', label: 'popover.kind.external' },
  model: { body: 'file', label: 'popover.kind.model' },
  transclusion: { body: 'file', label: 'popover.kind.page' },
  'folder-listing': { body: 'file', label: 'popover.kind.folder' },
};

/** The embed at `at`, opened in the popover. False when there is none, it resolves to no object, or no body is registered for its kind. */
export function openEmbedPopover(view: EditorView, at: number, mode: 'peek' | 'pinned'): boolean {
  const deps = view.state.facet(embedPopoverDeps);
  const embed = embedAt(view.state, at);
  if (!deps || !embed) return false;
  const { target } = embed.parts;
  const kind = KINDS[deps.resolved.get(target, true)?.kind.kind ?? ''];
  if (!kind) return false;
  closeCard(view);
  return openPopover(view, {
    from: embed.from, to: embed.to, kind: kind.body, mode,
    title: target, label: t(kind.label),
    open: () => deps.open(target),
    door: (el) => !!el.closest('.cm-hang[data-grip]'),
  });
}

/** What the resolver knows of the embed the popover is on, now. */
function envelopeAt(view: EditorView, target: PopoverTarget): AssetReferenceEnvelope | undefined {
  const embed = embedAt(view.state, target.from());
  return embed ? view.state.facet(embedPopoverDeps)?.resolved.get(embed.parts.target, true) : undefined;
}

/** The target as a file: its name, size and a picture or player. */
function fileBody(view: EditorView, target: PopoverTarget): PopoverBody {
  const dom = document.createElement('div');
  const fill = () => dom.replaceChildren(buildHoverDom(envelopeAt(view, target)));
  fill();
  return { dom, refresh: fill };
}

export function embedPopoverExtension(deps: EmbedPopoverDeps): Extension {
  return [
    popoverShellExtension(),
    embedPopoverDeps.of(deps),
    popoverBodies.of({ kind: 'file', make: fileBody }),
  ];
}
