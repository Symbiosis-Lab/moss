// The embed popover: what an embed brings in, in the popover shell (popover-shell.ts).
// This file knows embeds: which body a resolved target gets, and how a body is opened.
// The doors that open it are the margin tile, Cmd-hover and a key.

import { EditorView, keymap, ViewPlugin, type ViewUpdate } from '@codemirror/view';
import { refsResolvedEffect } from '../../../cm-reference-resolver';
import { Facet, Prec, type Extension } from '@codemirror/state';
import { extractImageTargets, inShortcodeBody, shortcodeBlockField, shortcodeBodyRanges } from '@symbiosis-lab/moss-syntax/cm6';
import { embedAt } from '../embed-lines';
import { buildHoverDom, type AssetReferenceEnvelope } from '../../../asset-preview';
import { assetBustQuery } from '../../../asset-bust';
import { closeCard, openCardAt, removeEmbed, replaceAsset } from '../../../cm-reference-card';
import { problemAt } from '../../../cm-problems';
import { t } from '../../../../i18n/index';
import { closePopover, openPopover, popoverBodies, popoverShellExtension, popoverState, type PopoverBody, type PopoverTarget } from './popover-shell';
import { pageBody, type PageBodyDeps } from './page-body';
import { pictureAt, pictureBody, previewHold, type PictureBodyDeps } from './picture-body';
import { widthFrame, type WidthFrame } from './width-frame';
import { factsAt, toolsFor } from './picture-tools';
import { embedPeekExtension } from './embed-peek';

/** The embed's resolution, as the reference cache holds it. */
export interface EmbedPopoverDeps {
  resolved: { get(text: string, isEmbed: boolean, wiki?: boolean): AssetReferenceEnvelope | undefined };
  /** Opens the original (what Cmd-click does). */
  open(target: string, wiki?: boolean): void;
  /** Writes the width option of the embed at `from`; null resets it. */
  setWidth(view: EditorView, from: number, width: string | null): void;
  /** The open page as built, for what a page or folder embed brings in; absent where nothing builds. */
  page?: PageBodyDeps;
  /** The open page's pictures and frame windows, for framing a picture; absent where nothing builds. */
  picture?: PictureBodyDeps;
  /** Where a file chosen for a missing target is written from; absent where there is no picker. */
  pick?: { pagePath: () => string; projectRoot: () => string | null };
}

export const embedPopoverDeps = Facet.define<EmbedPopoverDeps, EmbedPopoverDeps | null>({ combine: (all) => all[0] ?? null });

/** A resolved target's kind: the body it gets, and the word beside its name. Targets that resolve to no object (missing, ambiguous, an anchor) have none. */
const KINDS: Record<string, { body: string; label: Parameters<typeof t>[0] } | undefined> = {
  image: { body: 'picture', label: 'popover.kind.picture' },
  video: { body: 'width', label: 'popover.kind.file' },
  audio: { body: 'width', label: 'popover.kind.file' },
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

/** An open asked for before the page's references were resolved. */
const openWhenResolved = ViewPlugin.fromClass(class {
  private at: number | null = null;
  constructor(private readonly view: EditorView) {}
  wait(at: number | null): void { this.at = at; }
  update(u: ViewUpdate): void {
    if (this.at === null) return;
    if (u.docChanged) this.at = null;
    else if (u.transactions.some((tr) => tr.effects.some((e) => e.is(refsResolvedEffect)))) {
      const at = this.at;
      this.at = null;
      // Opening dispatches, which an update may not do.
      queueMicrotask(() => openEmbedPopover(this.view, at, 'pinned'));
    }
  }
});

/** The embed at `at`, or a fence's picture attribute, opened in the popover. False when there is none, it resolves to no object, or no body is registered for its kind. */
export function openEmbedPopover(view: EditorView, at: number, mode: 'peek' | 'pinned'): boolean {
  const deps = view.state.facet(embedPopoverDeps);
  const embed = pictureAt(view.state, at);
  if (!deps || !embed) return false;
  const { target } = embed;
  // A pinned open of any picture replaces one still waiting for its answer.
  if (mode === 'pinned') view.plugin(openWhenResolved)?.wait(null);
  const problem = problemAt(view.state, embed.from, embed.to);
  const missing = problem?.consequence === 'blocks';
  const answer = deps.resolved.get(target, true, embed.wiki);
  if (mode === 'pinned' && answer?.kind.kind === 'ambiguous-note' && problem) {
    closePopover(view);
    return openCardAt(view, problem.from);
  }
  const kind = missing ? MISSING : KINDS[answer?.kind.kind ?? ''];
  if (!kind) {
    // Pinned before the resolver has answered: it opens when the answer comes, unless the document changes first.
    if (mode === 'pinned' && !answer) view.plugin(openWhenResolved)?.wait(embed.from);
    return false;
  }
  closeCard(view);
  return openPopover(view, {
    from: embed.from, to: embed.to, kind: kind.body, mode,
    title: target, label: t(kind.label),
    open: missing ? undefined : () => deps.open(target, embed.wiki),
    door: (el) => !!el.closest('.cm-hang[data-grip]'),
  });
}

/** The popover of the embed at `at` (the caret), pinned; closed again when it is already open there. False when that is on no embed that has one. */
export function toggleEmbedPopover(view: EditorView, at = view.state.selection.main.head): boolean {
  const embed = pictureAt(view.state, at);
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
  const embed = pictureAt(view.state, target.from());
  return embed ? view.state.facet(embedPopoverDeps)?.resolved.get(embed.target, true, embed.wiki) : undefined;
}

/** Fills `into` with the file `read` finds, and again only when what is drawn changed: a build answers every reference with equal new envelopes, and a playing video must not restart. */
function fileDrawer(into: HTMLElement, read: () => AssetReferenceEnvelope | undefined): () => void {
  let drawn: string | undefined;
  return () => {
    const envelope = read();
    const key = JSON.stringify(envelope ?? null) + assetBustQuery(envelope?.resolved?.request_url ?? '');
    if (key === drawn && into.firstChild) return;
    drawn = key;
    into.replaceChildren(buildHoverDom(envelope));
  };
}

/** The target as a file: its name, size and a picture or player. */
function fileBody(view: EditorView, target: PopoverTarget): PopoverBody {
  const dom = document.createElement('div');
  const fill = fileDrawer(dom, () => envelopeAt(view, target));
  fill();
  return { dom, refresh: fill };
}

/** The width box of the embed the popover is on; null where the embed has no width of its own. */
const frameOf = (view: EditorView, target: PopoverTarget): WidthFrame | null =>
  widthFrame(view, target, (width) => view.state.facet(embedPopoverDeps)?.setWidth(view, target.from(), width));

/** The target as a file, in a box as wide as the embed is on the page, with the handle that sets that width. */
function widthBody(view: EditorView, target: PopoverTarget): PopoverBody {
  // A player or file in a fence body is sized by its cell, not by a width of its own.
  const inFence = !!view.state.field(shortcodeBlockField, false) && inShortcodeBody(shortcodeBodyRanges(view.state), target.from());
  const frame = inFence ? null : frameOf(view, target);
  if (!frame) return fileBody(view, target);
  const draw = fileDrawer(frame.content, () => envelopeAt(view, target));
  const fill = () => { frame.sync(); draw(); };
  fill();
  return { dom: frame.dom, refresh: fill, destroy: frame.destroy };
}

/** Without the engine a picture has no frames to crop in: it is the file, in its width box where the author's width applies. */
function pictureWithoutEngine(view: EditorView, target: PopoverTarget): PopoverBody {
  const facts = factsAt(view.state, target.from());
  return facts && toolsFor(facts, 0).resize ? widthBody(view, target) : fileBody(view, target);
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
    openWhenResolved,
    // Placeholder binding until the Edit menu item exists; Cmd-Y is Quick Look and Ctrl-Y is redo.
    Prec.high(keymap.of([{ key: 'Mod-Shift-y', run: (view) => toggleEmbedPopover(view) }])),
    popoverBodies.of({ kind: 'file', make: fileBody }),
    ...(deps.picture?.preview ? [previewHold] : []),
    popoverBodies.of({ kind: 'picture', make: (view, target) => deps.picture ? pictureBody(view, target, deps.picture, () => envelopeAt(view, target), () => fileBody(view, target), () => frameOf(view, target)) : pictureWithoutEngine(view, target) }),
    popoverBodies.of({ kind: 'width', make: widthBody }),
    popoverBodies.of({ kind: 'missing', make: missingBody }),
    popoverBodies.of({ kind: 'page', make: (view, target) => deps.page ? pageBody(view, target, deps.page, () => fileBody(view, target)) : fileBody(view, target) }),
  ];
}
