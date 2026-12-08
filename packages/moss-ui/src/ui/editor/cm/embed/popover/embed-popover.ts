// The embed popover: what an embed brings in, in the popover shell (popover-shell.ts).
// This file knows embeds: which body a resolved target gets, and how a body is opened.
// The doors that open it are the margin tile, Cmd-hover and a key.

import { EditorView, keymap } from '@codemirror/view';
import { Facet, Prec, type Extension } from '@codemirror/state';
import { extractImageTargets } from '@symbiosis-lab/moss-syntax/cm6';
import { embedAt } from '../../../cm-block-embeds';
import { buildHoverDom, type AssetReferenceEnvelope } from '../../../asset-preview';
import { createResizeController } from '../../../cm-resize-controller';
import { closeCard, removeEmbed, replaceAsset } from '../../../cm-reference-card';
import { problemAt } from '../../../cm-problems';
import { t } from '../../../../i18n/index';
import { closePopover, openPopover, popoverBodies, popoverShellExtension, popoverState, type PopoverBody, type PopoverTarget } from './popover-shell';
import { pageBody, type PageBodyDeps } from './page-body';
import { embedPeekExtension } from './embed-peek';

/** The embed's resolution, as the reference cache holds it. */
export interface EmbedPopoverDeps {
  resolved: { get(text: string, isEmbed: boolean): AssetReferenceEnvelope | undefined };
  /** Opens the original (what Cmd-click does). */
  open(target: string): void;
  /** Writes the width option of the embed at `from`; null resets it. */
  setWidth(view: EditorView, from: number, width: string | null): void;
  /** The open page as built, for what a page or folder embed brings in; absent where nothing builds. */
  page?: PageBodyDeps;
  /** Where a file chosen for a missing target is written from; absent where there is no picker. */
  pick?: { pagePath: () => string; projectRoot: () => string | null };
}

export const embedPopoverDeps = Facet.define<EmbedPopoverDeps, EmbedPopoverDeps | null>({ combine: (all) => all[0] ?? null });

/** A resolved target's kind: the body it gets, and the word beside its name. Targets that resolve to no object (missing, ambiguous, an anchor) have none. */
const KINDS: Record<string, { body: string; label: Parameters<typeof t>[0] } | undefined> = {
  image: { body: 'file', label: 'popover.kind.picture' },
  video: { body: 'file', label: 'popover.kind.file' },
  audio: { body: 'file', label: 'popover.kind.file' },
  notebook: { body: 'file', label: 'popover.kind.file' },
  table: { body: 'file', label: 'popover.kind.file' },
  pdf: { body: 'width', label: 'popover.kind.pdf' },
  iframe: { body: 'width', label: 'popover.kind.html' },
  'folder-index-iframe': { body: 'width', label: 'popover.kind.app' },
  external: { body: 'width', label: 'popover.kind.external' },
  model: { body: 'width', label: 'popover.kind.model' },
  transclusion: { body: 'page', label: 'popover.kind.page' },
  'folder-listing': { body: 'page', label: 'popover.kind.folder' },
};

/** A target the build cannot find: its body says what was looked for and offers the ways out. */
const MISSING = { body: 'missing', label: 'popover.kind.missing' } as const;

/** The embed at `at`, opened in the popover. False when there is none, it resolves to no object, or no body is registered for its kind. */
export function openEmbedPopover(view: EditorView, at: number, mode: 'peek' | 'pinned'): boolean {
  const deps = view.state.facet(embedPopoverDeps);
  const embed = embedAt(view.state, at);
  if (!deps || !embed) return false;
  const { target } = embed.parts;
  const missing = problemAt(view.state, embed.from, embed.to)?.consequence === 'blocks';
  const kind = missing ? MISSING : KINDS[deps.resolved.get(target, true)?.kind.kind ?? ''];
  if (!kind) return false;
  closeCard(view);
  return openPopover(view, {
    from: embed.from, to: embed.to, kind: kind.body, mode,
    title: target, label: t(kind.label),
    open: missing ? undefined : () => deps.open(target),
    door: (el) => !!el.closest('.cm-hang[data-grip]'),
  });
}

/** The popover of the embed at `at` (the caret), pinned; closed again when it is already open there. False when that is on no embed that has one. */
export function toggleEmbedPopover(view: EditorView, at = view.state.selection.main.head): boolean {
  const embed = embedAt(view.state, at);
  if (!embed) return false;
  const shown = popoverState(view);
  if (shown?.mode === 'pinned' && shown.from === embed.from) {
    closePopover(view);
    return true;
  }
  return openEmbedPopover(view, embed.from, 'pinned');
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

/** The target as a file, in a box as wide as the embed is on the page, with the handle that sets that width. The box's column is the page's text column. */
function widthBody(view: EditorView, target: PopoverTarget): PopoverBody {
  const dom = document.createElement('div');
  dom.className = 'moss-popover-width';
  const box = dom.appendChild(document.createElement('div'));
  box.className = 'moss-popover-width-box cm-lp-image-block';
  const content = box.appendChild(document.createElement('div'));
  const resize = createResizeController({
    wrapper: box,
    getContentWidth: () => dom.clientWidth,
    onCommit: (width) => view.state.facet(embedPopoverDeps)?.setWidth(view, target.from(), width),
    ariaLabel: t('editmisc.resize_embed'),
  });
  box.appendChild(resize.handle);
  let shown: AssetReferenceEnvelope | undefined;
  const fill = () => {
    box.style.width = embedAt(view.state, target.from())?.parts.width ?? '100%';
    const envelope = envelopeAt(view, target);
    // A redraw for its width alone must not reload the file.
    if (envelope !== shown || !content.firstChild) content.replaceChildren(buildHoverDom(envelope));
    shown = envelope;
  };
  fill();
  return { dom, refresh: fill, destroy: () => resize.destroy() };
}

/** The sentence the build's problem carries, then Choose a file… (where there is a picker) and Remove: a missing file has no width to set. */
function missingBody(view: EditorView, target: PopoverTarget): PopoverBody {
  const dom = document.createElement('div');
  dom.className = 'moss-popover-missing';
  const sentence = dom.appendChild(document.createElement('p'));
  const actions = dom.appendChild(document.createElement('div'));
  actions.className = 'moss-popover-actions';
  const action = (key: Parameters<typeof t>[0], run: (embed: { from: number; to: number }) => void) => {
    const b = actions.appendChild(document.createElement('button'));
    b.type = 'button';
    b.className = 'moss-popover-btn';
    b.textContent = t(key);
    b.addEventListener('click', () => {
      const embed = embedAt(view.state, target.from());
      if (embed) { closePopover(view); run(embed); }
    });
  };
  const pick = view.state.facet(embedPopoverDeps)?.pick;
  // Only the path is replaced: a wikilink embed keeps its brackets and options.
  const path = (embed: { from: number; to: number }) => extractImageTargets(view.state).find((t) => t.from >= embed.from && t.to <= embed.to);
  if (pick) action('problem.choose_file', (embed) => { const at = path(embed); if (at) void replaceAsset(view, at, pick); });
  action('problem.remove', (embed) => removeEmbed(view, embed));
  const fill = () => {
    const embed = embedAt(view.state, target.from());
    sentence.textContent = (embed && problemAt(view.state, embed.from, embed.to)?.sentence) ?? '';
  };
  fill();
  return { dom, refresh: fill };
}

export function embedPopoverExtension(deps: EmbedPopoverDeps): Extension {
  return [
    popoverShellExtension(),
    embedPopoverDeps.of(deps),
    embedPeekExtension,
    // Placeholder binding until the Edit menu item exists; Cmd-Y is Quick Look and Ctrl-Y is redo.
    Prec.high(keymap.of([{ key: 'Mod-Shift-y', run: (view) => toggleEmbedPopover(view) }])),
    popoverBodies.of({ kind: 'file', make: fileBody }),
    popoverBodies.of({ kind: 'width', make: widthBody }),
    popoverBodies.of({ kind: 'missing', make: missingBody }),
    popoverBodies.of({ kind: 'page', make: (view, target) => deps.page ? pageBody(view, target, deps.page, () => fileBody(view, target)) : fileBody(view, target) }),
  ];
}
